use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use simulator::fleet::malaga_fleet;
use simulator::output::{Output, run};

/// The driver app and the simulator send one position every 5 seconds.
const SEND_INTERVAL: Duration = Duration::from_secs(5);

/// Drives 10 fake vans on fixed routes in Málaga and sends their positions.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Time acceleration: 10 makes the vans drive 10 times faster.
    #[arg(long, default_value_t = 1.0, value_parser = parse_speed)]
    speed: f64,

    /// WebSocket that receives the positions.
    #[arg(
        long,
        env = "SIMULATOR_WS_URL",
        default_value = "ws://localhost:3000/ws/posiciones"
    )]
    url: String,

    /// Token sent as the first WebSocket message.
    #[arg(
        long,
        env = "SIMULATOR_TOKEN",
        hide_env_values = true,
        required_unless_present = "stdout"
    )]
    token: Option<String>,

    /// Print the positions as JSON lines instead of sending them.
    #[arg(long)]
    stdout: bool,
}

fn parse_speed(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(speed) if speed.is_finite() && speed > 0.0 => Ok(speed),
        _ => Err("must be a number greater than 0".to_owned()),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let output = match (cli.stdout, cli.token) {
        (true, _) => Output::Stdout,
        (false, Some(token)) => Output::WebSocket {
            url: cli.url,
            token,
        },
        // clap already requires the token when --stdout is missing.
        (false, None) => unreachable!(),
    };

    match run(&malaga_fleet(), cli.speed, SEND_INTERVAL, output).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("simulator stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn speed_must_be_positive() {
        assert_eq!(parse_speed("10"), Ok(10.0));
        assert!(parse_speed("0").is_err());
        assert!(parse_speed("-2").is_err());
        assert!(parse_speed("NaN").is_err());
        assert!(parse_speed("fast").is_err());
    }
}
